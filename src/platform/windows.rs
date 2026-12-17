use crate::model::keycode::KeyCode;
use crate::model::{EventKind, MouseButton, ScreenBounds};
use crate::platform::{
    InputListenerHandle, InputPlayer, PermissionHint, PermissionStatus, PlatformBackend,
    PlatformError, RawInputEvent, INJECTED_EVENT_MAGIC,
};
use std::mem::{size_of, zeroed};
use std::ptr;
use std::sync::{mpsc, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::Instant;
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
    KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_HWHEEL,
    MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP,
    MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK,
    MOUSEEVENTF_WHEEL, MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, MOUSEINPUT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, GetSystemMetrics, PostThreadMessageW, SetWindowsHookExW,
    UnhookWindowsHookEx, KBDLLHOOKSTRUCT, LLKHF_EXTENDED, MSG, MSLLHOOKSTRUCT, SM_CXVIRTUALSCREEN,
    SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, WHEEL_DELTA, WH_KEYBOARD_LL,
    WH_MOUSE_LL, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP,
    WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_QUIT, WM_RBUTTONDOWN, WM_RBUTTONUP,
    WM_SYSKEYDOWN, WM_SYSKEYUP, WM_XBUTTONDOWN, WM_XBUTTONUP, XBUTTON1,
};

static ACTIVE_HOOK_TX: OnceLock<Mutex<Option<mpsc::Sender<RawInputEvent>>>> = OnceLock::new();

fn hook_tx_slot() -> &'static Mutex<Option<mpsc::Sender<RawInputEvent>>> {
    ACTIVE_HOOK_TX.get_or_init(|| Mutex::new(None))
}

fn send_from_hook(ev: RawInputEvent) {
    if let Ok(guard) = hook_tx_slot().try_lock() {
        if let Some(tx) = guard.as_ref() {
            let _ = tx.send(ev);
        }
    }
}

pub struct WindowsBackend;

impl WindowsBackend {
    pub fn new() -> Self {
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }
        Self
    }
}

impl PlatformBackend for WindowsBackend {
    fn name(&self) -> &'static str {
        "Windows (Win32 Hooks + SendInput)"
    }

    fn check_permissions(&self) -> PermissionStatus {
        PermissionStatus {
            can_record: true,
            can_play: true,
            backend_name: self.name(),
            guidance: vec![PermissionHint {
                title: "UIPI / Elevated Windows Note".to_string(),
                detail: "Standard desktop apps work without elevation. To automate windows running as Administrator, launch Macro Recorder as Administrator.".to_string(),
                command: None,
            }],
        }
    }

    fn open_permission_settings(&self) -> Result<(), PlatformError> {
        Ok(())
    }

    fn virtual_screen_bounds(&self) -> ScreenBounds {
        unsafe {
            let x = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let y = GetSystemMetrics(SM_YVIRTUALSCREEN);
            let w = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1) as u32;
            let h = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1) as u32;
            ScreenBounds {
                x,
                y,
                width: w,
                height: h,
            }
        }
    }

    fn start_listener(
        &self,
        callback: Box<dyn Fn(RawInputEvent) + Send + 'static>,
    ) -> Result<Box<dyn InputListenerHandle>, PlatformError> {
        let (ev_tx, ev_rx) = mpsc::channel::<RawInputEvent>();
        *hook_tx_slot().lock().unwrap() = Some(ev_tx);

        // Offload callback processing so WH_KEYBOARD_LL / WH_MOUSE_LL never block
        // and never trip Windows' LowLevelHooksTimeout watchdog.
        let dispatch_join = thread::spawn(move || {
            while let Ok(raw) = ev_rx.recv() {
                callback(raw);
            }
        });

        let (tx, rx) = mpsc::channel::<Result<u32, PlatformError>>();

        let join = thread::spawn(move || unsafe {
            let tid = GetCurrentThreadId();
            let kbd_hook =
                SetWindowsHookExW(WH_KEYBOARD_LL, Some(kbd_hook_proc), ptr::null_mut(), 0);
            let mouse_hook =
                SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook_proc), ptr::null_mut(), 0);

            if kbd_hook.is_null() || mouse_hook.is_null() {
                if !kbd_hook.is_null() {
                    UnhookWindowsHookEx(kbd_hook);
                }
                if !mouse_hook.is_null() {
                    UnhookWindowsHookEx(mouse_hook);
                }
                let _ = tx.send(Err(PlatformError::InitFailed(
                    "SetWindowsHookExW failed".to_string(),
                )));
                return;
            }

            let _ = tx.send(Ok(tid));

            let mut msg: MSG = zeroed();
            while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {}

            UnhookWindowsHookEx(kbd_hook);
            UnhookWindowsHookEx(mouse_hook);
        });

        let thread_id = match rx.recv() {
            Ok(Ok(tid)) => tid,
            Ok(Err(err)) => {
                *hook_tx_slot().lock().unwrap() = None;
                let _ = join.join();
                let _ = dispatch_join.join();
                return Err(err);
            }
            Err(_) => {
                *hook_tx_slot().lock().unwrap() = None;
                let _ = join.join();
                let _ = dispatch_join.join();
                return Err(PlatformError::InitFailed(
                    "Windows hook thread exited unexpectedly".to_string(),
                ));
            }
        };

        Ok(Box::new(WinListenerHandle {
            thread_id,
            join: Some(join),
            dispatch_join: Some(dispatch_join),
        }))
    }

    fn create_player(&self) -> Result<Box<dyn InputPlayer>, PlatformError> {
        Ok(Box::new(WinPlayer {
            bounds: self.virtual_screen_bounds(),
        }))
    }
}

unsafe extern "system" fn kbd_hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let info = &*(lparam as *const KBDLLHOOKSTRUCT);
        if info.dwExtraInfo != INJECTED_EVENT_MAGIC as usize {
            let extended = (info.flags & LLKHF_EXTENDED) != 0;
            let key = KeyCode::from_windows_scancode(info.scanCode as u16, extended);
            let kind = match wparam as u32 {
                WM_KEYDOWN | WM_SYSKEYDOWN => Some(EventKind::KeyDown { key }),
                WM_KEYUP | WM_SYSKEYUP => Some(EventKind::KeyUp { key }),
                _ => None,
            };
            if let Some(kind) = kind {
                send_from_hook(RawInputEvent {
                    timestamp: Instant::now(),
                    kind,
                });
            }
        }
    }
    CallNextHookEx(ptr::null_mut(), code, wparam, lparam)
}

unsafe extern "system" fn mouse_hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let info = &*(lparam as *const MSLLHOOKSTRUCT);
        if info.dwExtraInfo != INJECTED_EVENT_MAGIC as usize {
            let now = Instant::now();
            let x = info.pt.x as f64;
            let y = info.pt.y as f64;
            let emit = |kind: EventKind| {
                send_from_hook(RawInputEvent {
                    timestamp: now,
                    kind,
                });
            };

            match wparam as u32 {
                WM_MOUSEMOVE => emit(EventKind::MouseMoveAbs { x, y }),
                WM_LBUTTONDOWN => {
                    emit(EventKind::MouseMoveAbs { x, y });
                    emit(EventKind::MouseDown {
                        button: MouseButton::Left,
                    });
                }
                WM_LBUTTONUP => {
                    emit(EventKind::MouseMoveAbs { x, y });
                    emit(EventKind::MouseUp {
                        button: MouseButton::Left,
                    });
                }
                WM_RBUTTONDOWN => {
                    emit(EventKind::MouseMoveAbs { x, y });
                    emit(EventKind::MouseDown {
                        button: MouseButton::Right,
                    });
                }
                WM_RBUTTONUP => {
                    emit(EventKind::MouseMoveAbs { x, y });
                    emit(EventKind::MouseUp {
                        button: MouseButton::Right,
                    });
                }
                WM_MBUTTONDOWN => {
                    emit(EventKind::MouseMoveAbs { x, y });
                    emit(EventKind::MouseDown {
                        button: MouseButton::Middle,
                    });
                }
                WM_MBUTTONUP => {
                    emit(EventKind::MouseMoveAbs { x, y });
                    emit(EventKind::MouseUp {
                        button: MouseButton::Middle,
                    });
                }
                WM_XBUTTONDOWN | WM_XBUTTONUP => {
                    let hi = ((info.mouseData >> 16) & 0xFFFF) as u16;
                    let button = if hi == XBUTTON1 {
                        MouseButton::Back
                    } else {
                        MouseButton::Forward
                    };
                    emit(EventKind::MouseMoveAbs { x, y });
                    if wparam as u32 == WM_XBUTTONDOWN {
                        emit(EventKind::MouseDown { button });
                    } else {
                        emit(EventKind::MouseUp { button });
                    }
                }
                WM_MOUSEWHEEL => {
                    let delta = ((info.mouseData >> 16) as i16) as i32 / WHEEL_DELTA as i32;
                    if delta != 0 {
                        emit(EventKind::MouseScroll { dx: 0, dy: delta });
                    }
                }
                WM_MOUSEHWHEEL => {
                    let delta = ((info.mouseData >> 16) as i16) as i32 / WHEEL_DELTA as i32;
                    if delta != 0 {
                        emit(EventKind::MouseScroll { dx: delta, dy: 0 });
                    }
                }
                _ => {}
            }
        }
    }
    CallNextHookEx(ptr::null_mut(), code, wparam, lparam)
}

struct WinListenerHandle {
    thread_id: u32,
    join: Option<JoinHandle<()>>,
    dispatch_join: Option<JoinHandle<()>>,
}

impl InputListenerHandle for WinListenerHandle {
    fn stop(mut self: Box<Self>) {
        unsafe {
            let _ = PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0);
        }
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
        *hook_tx_slot().lock().unwrap() = None;
        if let Some(dj) = self.dispatch_join.take() {
            let _ = dj.join();
        }
    }
}

struct WinPlayer {
    bounds: ScreenBounds,
}

impl WinPlayer {
    fn send(&self, input: INPUT) -> Result<(), PlatformError> {
        let sent = unsafe { SendInput(1, &input, size_of::<INPUT>() as i32) };
        if sent == 0 {
            return Err(PlatformError::InjectFailed(
                "SendInput returned 0".to_string(),
            ));
        }
        Ok(())
    }

    fn mouse_input(dx: i32, dy: i32, mouse_data: u32, flags: u32) -> INPUT {
        INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx,
                    dy,
                    mouseData: mouse_data,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: INJECTED_EVENT_MAGIC as usize,
                },
            },
        }
    }
}

impl InputPlayer for WinPlayer {
    fn inject(&mut self, event: &EventKind) -> Result<(), PlatformError> {
        match *event {
            EventKind::MouseMoveAbs { x, y } => {
                let norm_x = (((x - self.bounds.x as f64) * 65535.0)
                    / (self.bounds.width.saturating_sub(1).max(1) as f64))
                    .round() as i32;
                let norm_y = (((y - self.bounds.y as f64) * 65535.0)
                    / (self.bounds.height.saturating_sub(1).max(1) as f64))
                    .round() as i32;
                self.send(Self::mouse_input(
                    norm_x,
                    norm_y,
                    0,
                    MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                ))
            }
            EventKind::MouseMoveRel { dx, dy } => {
                self.send(Self::mouse_input(dx, dy, 0, MOUSEEVENTF_MOVE))
            }
            EventKind::MouseDown { button } => {
                let (flags, data) = match button {
                    MouseButton::Left => (MOUSEEVENTF_LEFTDOWN, 0),
                    MouseButton::Right => (MOUSEEVENTF_RIGHTDOWN, 0),
                    MouseButton::Middle => (MOUSEEVENTF_MIDDLEDOWN, 0),
                    MouseButton::Back => (MOUSEEVENTF_XDOWN, 1),
                    MouseButton::Forward => (MOUSEEVENTF_XDOWN, 2),
                };
                self.send(Self::mouse_input(0, 0, data, flags))
            }
            EventKind::MouseUp { button } => {
                let (flags, data) = match button {
                    MouseButton::Left => (MOUSEEVENTF_LEFTUP, 0),
                    MouseButton::Right => (MOUSEEVENTF_RIGHTUP, 0),
                    MouseButton::Middle => (MOUSEEVENTF_MIDDLEUP, 0),
                    MouseButton::Back => (MOUSEEVENTF_XUP, 1),
                    MouseButton::Forward => (MOUSEEVENTF_XUP, 2),
                };
                self.send(Self::mouse_input(0, 0, data, flags))
            }
            EventKind::MouseScroll { dx, dy } => {
                if dy != 0 {
                    let amount = (dy * WHEEL_DELTA as i32) as u32;
                    self.send(Self::mouse_input(0, 0, amount, MOUSEEVENTF_WHEEL))?;
                }
                if dx != 0 {
                    let amount = (dx * WHEEL_DELTA as i32) as u32;
                    self.send(Self::mouse_input(0, 0, amount, MOUSEEVENTF_HWHEEL))?;
                }
                Ok(())
            }
            EventKind::KeyDown { key } | EventKind::KeyUp { key } => {
                let is_up = matches!(event, EventKind::KeyUp { .. });
                if let Some((scan, extended)) = key.to_windows_scancode() {
                    let mut flags = KEYEVENTF_SCANCODE;
                    if extended {
                        flags |= KEYEVENTF_EXTENDEDKEY;
                    }
                    if is_up {
                        flags |= KEYEVENTF_KEYUP;
                    }
                    let input = INPUT {
                        r#type: INPUT_KEYBOARD,
                        Anonymous: INPUT_0 {
                            ki: KEYBDINPUT {
                                wVk: 0,
                                wScan: scan,
                                dwFlags: flags,
                                time: 0,
                                dwExtraInfo: INJECTED_EVENT_MAGIC as usize,
                            },
                        },
                    };
                    self.send(input)?;
                }
                Ok(())
            }
        }
    }
}
