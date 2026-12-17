#![allow(non_upper_case_globals)]

use crate::model::keycode::KeyCode;
use crate::model::{EventKind, MouseButton, ScreenBounds};
use crate::platform::{
    InputListenerHandle, InputPlayer, PermissionHint, PermissionStatus, PlatformBackend,
    PlatformError, RawInputEvent, INJECTED_EVENT_MAGIC,
};
use std::collections::HashSet;
use std::ffi::c_void;
use std::process::Command;
use std::ptr;
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use std::time::Instant;

// --- CoreFoundation & CoreGraphics FFI bindings ---

type CFAllocatorRef = *const c_void;
type CFMachPortRef = *mut c_void;
type CFRunLoopRef = *mut c_void;
type CFRunLoopSourceRef = *mut c_void;
type CFStringRef = *const c_void;
type CFDictionaryRef = *const c_void;
type CGEventTapProxy = *mut c_void;
type CGEventRef = *mut c_void;
type CGEventSourceRef = *mut c_void;

#[repr(C)]
#[derive(Debug, Clone, Copy)]
struct CGPoint {
    x: f64,
    y: f64,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
struct CGSize {
    width: f64,
    height: f64,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
struct CGRect {
    origin: CGPoint,
    size: CGSize,
}

type CGEventTapCallBack = extern "C" fn(
    proxy: CGEventTapProxy,
    event_type: u32,
    event: CGEventRef,
    user_info: *mut c_void,
) -> CGEventRef;

// CGEventTap constants
const kCGHIDEventTap: u32 = 0;
const kCGHeadInsertEventTap: u32 = 0;
const kCGEventTapOptionDefault: u32 = 0;
const kCGEventTapOptionListenOnly: u32 = 1;
const kCGEventSourceStateCombinedSessionState: i32 = 0;
const kCGScrollEventUnitLine: u32 = 1;

// CGEventType constants
const kCGEventLeftMouseDown: u32 = 1;
const kCGEventLeftMouseUp: u32 = 2;
const kCGEventRightMouseDown: u32 = 3;
const kCGEventRightMouseUp: u32 = 4;
const kCGEventMouseMoved: u32 = 5;
const kCGEventLeftMouseDragged: u32 = 6;
const kCGEventRightMouseDragged: u32 = 7;
const kCGEventKeyDown: u32 = 10;
const kCGEventKeyUp: u32 = 11;
const kCGEventFlagsChanged: u32 = 12;
const kCGEventScrollWheel: u32 = 22;
const kCGEventOtherMouseDown: u32 = 25;
const kCGEventOtherMouseUp: u32 = 26;
const kCGEventOtherMouseDragged: u32 = 27;
const kCGEventTapDisabledByTimeout: u32 = 0xFFFFFFFE;
const kCGEventTapDisabledByUserInput: u32 = 0xFFFFFFFF;

// CGEventField constants
const kCGMouseEventClickState: u32 = 1;
const kCGMouseEventButtonNumber: u32 = 3;
const kCGKeyboardEventKeycode: u32 = 9;
const kCGScrollWheelEventDeltaAxis1: u32 = 11;
const kCGScrollWheelEventDeltaAxis2: u32 = 12;
const kCGEventSourceUserData: u32 = 42;

// CGMouseButton constants
const kCGMouseButtonLeft: u32 = 0;
const kCGMouseButtonRight: u32 = 1;
const kCGMouseButtonCenter: u32 = 2;

// Device-dependent modifier masks for FlagsChanged left/right edge detection
const NX_DEVICELCTLKEYMASK: u64 = 0x0000_0001;
const NX_DEVICELSHIFTKEYMASK: u64 = 0x0000_0002;
const NX_DEVICERSHIFTKEYMASK: u64 = 0x0000_0004;
const NX_DEVICELCMDKEYMASK: u64 = 0x0000_0008;
const NX_DEVICERCMDKEYMASK: u64 = 0x0000_0010;
const NX_DEVICELALTKEYMASK: u64 = 0x0000_0020;
const NX_DEVICERALTKEYMASK: u64 = 0x0000_0040;
const NX_DEVICERCTLKEYMASK: u64 = 0x0000_2000;

// High-level CGEventFlags masks
const kCGEventFlagMaskAlphaShift: u64 = 0x0001_0000;
const kCGEventFlagMaskShift: u64 = 0x0002_0000;
const kCGEventFlagMaskControl: u64 = 0x0004_0000;
const kCGEventFlagMaskAlternate: u64 = 0x0008_0000;
const kCGEventFlagMaskCommand: u64 = 0x0010_0000;

// Combined mask of all modifier bits (high-level + left/right device bits)
// so we can overwrite only modifier state while preserving internal macOS flags
// such as NX_NONCOALESCEDMASK (0x100).
const ALL_MODIFIER_FLAGS_MASK: u64 = kCGEventFlagMaskAlphaShift
    | kCGEventFlagMaskShift
    | kCGEventFlagMaskControl
    | kCGEventFlagMaskAlternate
    | kCGEventFlagMaskCommand
    | NX_DEVICELCTLKEYMASK
    | NX_DEVICERCTLKEYMASK
    | NX_DEVICELSHIFTKEYMASK
    | NX_DEVICERSHIFTKEYMASK
    | NX_DEVICELCMDKEYMASK
    | NX_DEVICERCMDKEYMASK
    | NX_DEVICELALTKEYMASK
    | NX_DEVICERALTKEYMASK;

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    static kCFRunLoopCommonModes: CFStringRef;
    fn CFRunLoopGetCurrent() -> CFRunLoopRef;
    fn CFRunLoopRun();
    fn CFRunLoopStop(rl: CFRunLoopRef);
    fn CFRunLoopAddSource(rl: CFRunLoopRef, source: CFRunLoopSourceRef, mode: CFStringRef);
    fn CFMachPortCreateRunLoopSource(
        allocator: CFAllocatorRef,
        port: CFMachPortRef,
        order: isize,
    ) -> CFRunLoopSourceRef;
    fn CFRetain(cf: *const c_void) -> *const c_void;
    fn CFRelease(cf: *const c_void);
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGPreflightListenEventAccess() -> bool;
    fn CGRequestListenEventAccess() -> bool;
    fn CGEventTapCreate(
        tap: u32,
        place: u32,
        options: u32,
        events_of_interest: u64,
        callback: CGEventTapCallBack,
        user_info: *mut c_void,
    ) -> CFMachPortRef;
    fn CGEventTapEnable(tap: CFMachPortRef, enable: bool);
    fn CGEventGetLocation(event: CGEventRef) -> CGPoint;
    fn CGEventGetIntegerValueField(event: CGEventRef, field: u32) -> i64;
    fn CGEventSetIntegerValueField(event: CGEventRef, field: u32, value: i64);
    fn CGEventGetFlags(event: CGEventRef) -> u64;
    fn CGEventSetFlags(event: CGEventRef, flags: u64);
    fn CGEventSetType(event: CGEventRef, event_type: u32);
    fn CGEventSourceCreate(state_id: i32) -> CGEventSourceRef;
    fn CGEventCreate(source: CGEventSourceRef) -> CGEventRef;
    fn CGEventCreateMouseEvent(
        source: CGEventSourceRef,
        mouse_type: u32,
        mouse_cursor_position: CGPoint,
        mouse_button: u32,
    ) -> CGEventRef;
    fn CGEventCreateKeyboardEvent(
        source: CGEventSourceRef,
        virtual_key: u16,
        key_down: bool,
    ) -> CGEventRef;
    fn CGEventCreateScrollWheelEvent(
        source: CGEventSourceRef,
        units: u32,
        wheel_count: u32,
        wheel1: i32,
        wheel2: i32,
    ) -> CGEventRef;
    fn CGEventPost(tap: u32, event: CGEventRef);
    fn CGGetActiveDisplayList(
        max_displays: u32,
        active_displays: *mut u32,
        display_count: *mut u32,
    ) -> i32;
    fn CGDisplayBounds(display: u32) -> CGRect;
}

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXIsProcessTrustedWithOptions(options: CFDictionaryRef) -> bool;
}

pub struct MacOsBackend;

impl MacOsBackend {
    pub fn new() -> Self {
        Self
    }
}

impl PlatformBackend for MacOsBackend {
    fn name(&self) -> &'static str {
        "macOS (CoreGraphics)"
    }

    fn check_permissions(&self) -> PermissionStatus {
        let accessibility = unsafe { AXIsProcessTrusted() };
        let input_monitoring = unsafe { CGPreflightListenEventAccess() };

        let mut guidance = Vec::new();
        if !input_monitoring {
            guidance.push(PermissionHint {
                title: "Input Monitoring Required (Recording & Hotkeys)".to_string(),
                detail: "Grant Input Monitoring permission in System Settings → Privacy & Security → Input Monitoring, then restart or click Re-check.".to_string(),
                command: None,
            });
        }
        if !accessibility {
            guidance.push(PermissionHint {
                title: "Accessibility Required (Playback)".to_string(),
                detail: "Grant Accessibility permission in System Settings → Privacy & Security → Accessibility so macro playback can send mouse and keyboard events.".to_string(),
                command: None,
            });
        }

        PermissionStatus {
            can_record: input_monitoring,
            can_play: accessibility,
            backend_name: self.name(),
            guidance,
        }
    }

    fn open_permission_settings(&self) -> Result<(), PlatformError> {
        let accessibility = unsafe { AXIsProcessTrusted() };
        let input_monitoring = unsafe { CGPreflightListenEventAccess() };

        if !input_monitoring {
            unsafe {
                let _ = CGRequestListenEventAccess();
            }
            let _ = Command::new("open")
                .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_ListenEvent")
                .spawn();
        }
        if !accessibility {
            // Trigger native prompt if not yet registered, and open Accessibility settings pane.
            unsafe {
                let _ = AXIsProcessTrustedWithOptions(ptr::null());
            }
            let _ = Command::new("open")
                .arg(
                    "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility",
                )
                .spawn();
        }
        Ok(())
    }

    fn virtual_screen_bounds(&self) -> ScreenBounds {
        let mut displays = [0u32; 16];
        let mut count = 0u32;
        let err = unsafe { CGGetActiveDisplayList(16, displays.as_mut_ptr(), &mut count) };
        if err != 0 || count == 0 {
            return ScreenBounds::default();
        }

        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;

        for &disp in &displays[..count as usize] {
            let b = unsafe { CGDisplayBounds(disp) };
            min_x = min_x.min(b.origin.x);
            min_y = min_y.min(b.origin.y);
            max_x = max_x.max(b.origin.x + b.size.width);
            max_y = max_y.max(b.origin.y + b.size.height);
        }

        ScreenBounds {
            x: min_x.round() as i32,
            y: min_y.round() as i32,
            width: (max_x - min_x).max(1.0).round() as u32,
            height: (max_y - min_y).max(1.0).round() as u32,
        }
    }

    fn start_listener(
        &self,
        callback: Box<dyn Fn(RawInputEvent) + Send + 'static>,
    ) -> Result<Box<dyn InputListenerHandle>, PlatformError> {
        let (tx, rx) = mpsc::channel::<Result<usize, PlatformError>>();
        let (ev_tx, ev_rx) = mpsc::channel::<RawInputEvent>();

        // Offload callback processing to a dedicated worker thread so the OS
        // CGEventTap callback never blocks or triggers macOS's watchdog timeout.
        let dispatch_join = thread::spawn(move || {
            while let Ok(raw) = ev_rx.recv() {
                callback(raw);
            }
        });

        // Prefer Default tap when Accessibility is granted (receives keyboard + mouse reliably);
        // fall back to ListenOnly when only Input Monitoring is granted.
        let prefer_default = unsafe { AXIsProcessTrusted() };

        let join = thread::spawn(move || {
            let mask: u64 = (1 << kCGEventLeftMouseDown)
                | (1 << kCGEventLeftMouseUp)
                | (1 << kCGEventRightMouseDown)
                | (1 << kCGEventRightMouseUp)
                | (1 << kCGEventMouseMoved)
                | (1 << kCGEventLeftMouseDragged)
                | (1 << kCGEventRightMouseDragged)
                | (1 << kCGEventKeyDown)
                | (1 << kCGEventKeyUp)
                | (1 << kCGEventFlagsChanged)
                | (1 << kCGEventScrollWheel)
                | (1 << kCGEventOtherMouseDown)
                | (1 << kCGEventOtherMouseUp)
                | (1 << kCGEventOtherMouseDragged);

            let ctx = Box::new(TapContext {
                tx: ev_tx,
                tap_port: ptr::null_mut(),
            });
            let ctx_ptr = Box::into_raw(ctx);

            let primary_opt = if prefer_default {
                kCGEventTapOptionDefault
            } else {
                kCGEventTapOptionListenOnly
            };
            let mut tap = unsafe {
                CGEventTapCreate(
                    kCGHIDEventTap,
                    kCGHeadInsertEventTap,
                    primary_opt,
                    mask,
                    event_tap_callback,
                    ctx_ptr as *mut c_void,
                )
            };
            if tap.is_null() && primary_opt == kCGEventTapOptionDefault {
                tap = unsafe {
                    CGEventTapCreate(
                        kCGHIDEventTap,
                        kCGHeadInsertEventTap,
                        kCGEventTapOptionListenOnly,
                        mask,
                        event_tap_callback,
                        ctx_ptr as *mut c_void,
                    )
                };
            }

            if tap.is_null() {
                unsafe {
                    drop(Box::from_raw(ctx_ptr));
                }
                let _ = tx.send(Err(PlatformError::PermissionDenied(
                    "Could not create macOS CGEventTap. Grant Input Monitoring & Accessibility in System Settings, then restart the app.".to_string(),
                )));
                return;
            }

            unsafe {
                (*ctx_ptr).tap_port = tap;
                let source = CFMachPortCreateRunLoopSource(ptr::null(), tap, 0);
                let run_loop = CFRunLoopGetCurrent();
                CFRetain(run_loop as *const c_void);
                CFRunLoopAddSource(run_loop, source, kCFRunLoopCommonModes);
                CGEventTapEnable(tap, true);

                let _ = tx.send(Ok(run_loop as usize));

                CFRunLoopRun();

                CGEventTapEnable(tap, false);
                CFRelease(source as *const c_void);
                CFRelease(tap as *const c_void);
                CFRelease(run_loop as *const c_void);
                drop(Box::from_raw(ctx_ptr));
            }
        });

        let run_loop_addr = rx.recv().map_err(|_| {
            PlatformError::InitFailed("macOS event tap thread exited unexpectedly".to_string())
        })??;

        Ok(Box::new(MacListenerHandle {
            run_loop_addr,
            join: Some(join),
            dispatch_join: Some(dispatch_join),
        }))
    }

    fn create_player(&self) -> Result<Box<dyn InputPlayer>, PlatformError> {
        if !unsafe { AXIsProcessTrusted() } {
            return Err(PlatformError::PermissionDenied(
                "Accessibility permission is required on macOS for playback.".to_string(),
            ));
        }
        let source = unsafe { CGEventSourceCreate(kCGEventSourceStateCombinedSessionState) };
        let initial_cursor = unsafe {
            let probe = CGEventCreate(ptr::null_mut());
            if probe.is_null() {
                CGPoint { x: 0.0, y: 0.0 }
            } else {
                let pt = CGEventGetLocation(probe);
                CFRelease(probe as *const c_void);
                pt
            }
        };
        Ok(Box::new(MacPlayer {
            source,
            cursor: initial_cursor,
            held_buttons: HashSet::new(),
            held_keys: HashSet::new(),
            last_click: None,
            current_click_state: 1,
        }))
    }
}

struct TapContext {
    tx: mpsc::Sender<RawInputEvent>,
    tap_port: CFMachPortRef,
}

extern "C" fn event_tap_callback(
    _proxy: CGEventTapProxy,
    event_type: u32,
    event: CGEventRef,
    user_info: *mut c_void,
) -> CGEventRef {
    if user_info.is_null() {
        return event;
    }
    let ctx = unsafe { &mut *(user_info as *mut TapContext) };

    if event_type == kCGEventTapDisabledByTimeout || event_type == kCGEventTapDisabledByUserInput {
        if !ctx.tap_port.is_null() {
            unsafe {
                CGEventTapEnable(ctx.tap_port, true);
            }
        }
        return event;
    }

    // Ignore events injected by our own playback engine.
    let user_data = unsafe { CGEventGetIntegerValueField(event, kCGEventSourceUserData) };
    if user_data == INJECTED_EVENT_MAGIC {
        return event;
    }

    let now = Instant::now();
    let kind = match event_type {
        kCGEventMouseMoved
        | kCGEventLeftMouseDragged
        | kCGEventRightMouseDragged
        | kCGEventOtherMouseDragged => {
            let pt = unsafe { CGEventGetLocation(event) };
            Some(EventKind::MouseMoveAbs { x: pt.x, y: pt.y })
        }
        kCGEventLeftMouseDown => {
            let pt = unsafe { CGEventGetLocation(event) };
            let _ = ctx.tx.send(RawInputEvent {
                timestamp: now,
                kind: EventKind::MouseMoveAbs { x: pt.x, y: pt.y },
            });
            Some(EventKind::MouseDown {
                button: MouseButton::Left,
            })
        }
        kCGEventLeftMouseUp => {
            let pt = unsafe { CGEventGetLocation(event) };
            let _ = ctx.tx.send(RawInputEvent {
                timestamp: now,
                kind: EventKind::MouseMoveAbs { x: pt.x, y: pt.y },
            });
            Some(EventKind::MouseUp {
                button: MouseButton::Left,
            })
        }
        kCGEventRightMouseDown => {
            let pt = unsafe { CGEventGetLocation(event) };
            let _ = ctx.tx.send(RawInputEvent {
                timestamp: now,
                kind: EventKind::MouseMoveAbs { x: pt.x, y: pt.y },
            });
            Some(EventKind::MouseDown {
                button: MouseButton::Right,
            })
        }
        kCGEventRightMouseUp => {
            let pt = unsafe { CGEventGetLocation(event) };
            let _ = ctx.tx.send(RawInputEvent {
                timestamp: now,
                kind: EventKind::MouseMoveAbs { x: pt.x, y: pt.y },
            });
            Some(EventKind::MouseUp {
                button: MouseButton::Right,
            })
        }
        kCGEventOtherMouseDown | kCGEventOtherMouseUp => {
            let pt = unsafe { CGEventGetLocation(event) };
            let btn_num = unsafe { CGEventGetIntegerValueField(event, kCGMouseEventButtonNumber) };
            let button = match btn_num {
                2 => MouseButton::Middle,
                3 => MouseButton::Back,
                4 => MouseButton::Forward,
                _ => MouseButton::Middle,
            };
            let _ = ctx.tx.send(RawInputEvent {
                timestamp: now,
                kind: EventKind::MouseMoveAbs { x: pt.x, y: pt.y },
            });
            if event_type == kCGEventOtherMouseDown {
                Some(EventKind::MouseDown { button })
            } else {
                Some(EventKind::MouseUp { button })
            }
        }
        kCGEventScrollWheel => {
            let dy = unsafe { CGEventGetIntegerValueField(event, kCGScrollWheelEventDeltaAxis1) };
            let dx = unsafe { CGEventGetIntegerValueField(event, kCGScrollWheelEventDeltaAxis2) };
            if dx != 0 || dy != 0 {
                Some(EventKind::MouseScroll {
                    dx: dx as i32,
                    dy: dy as i32,
                })
            } else {
                None
            }
        }
        kCGEventKeyDown => {
            let code =
                unsafe { CGEventGetIntegerValueField(event, kCGKeyboardEventKeycode) } as u16;
            Some(EventKind::KeyDown {
                key: KeyCode::from_macos_keycode(code),
            })
        }
        kCGEventKeyUp => {
            let code =
                unsafe { CGEventGetIntegerValueField(event, kCGKeyboardEventKeycode) } as u16;
            Some(EventKind::KeyUp {
                key: KeyCode::from_macos_keycode(code),
            })
        }
        kCGEventFlagsChanged => {
            let code =
                unsafe { CGEventGetIntegerValueField(event, kCGKeyboardEventKeycode) } as u16;
            let flags = unsafe { CGEventGetFlags(event) };
            let key = KeyCode::from_macos_keycode(code);
            let Some(is_down) = modifier_flag_is_down(key, flags) else {
                return event;
            };
            if is_down {
                Some(EventKind::KeyDown { key })
            } else {
                Some(EventKind::KeyUp { key })
            }
        }
        _ => None,
    };

    if let Some(kind) = kind {
        let _ = ctx.tx.send(RawInputEvent {
            timestamp: now,
            kind,
        });
    }

    event
}

struct MacListenerHandle {
    run_loop_addr: usize,
    join: Option<JoinHandle<()>>,
    dispatch_join: Option<JoinHandle<()>>,
}

impl InputListenerHandle for MacListenerHandle {
    fn stop(mut self: Box<Self>) {
        if self.run_loop_addr != 0 {
            unsafe {
                CFRunLoopStop(self.run_loop_addr as CFRunLoopRef);
            }
            self.run_loop_addr = 0;
        }
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
        if let Some(dj) = self.dispatch_join.take() {
            let _ = dj.join();
        }
    }
}

struct MacPlayer {
    source: CGEventSourceRef,
    cursor: CGPoint,
    held_buttons: HashSet<MouseButton>,
    held_keys: HashSet<KeyCode>,
    last_click: Option<(Instant, MouseButton, f64, f64)>,
    current_click_state: i64,
}

// SAFETY: `CGEventSourceRef` is only accessed from the single playback worker thread.
unsafe impl Send for MacPlayer {}

impl Drop for MacPlayer {
    fn drop(&mut self) {
        if !self.source.is_null() {
            unsafe {
                CFRelease(self.source as *const c_void);
            }
            self.source = ptr::null_mut();
        }
    }
}

fn modifier_flag_is_down(key: KeyCode, flags: u64) -> Option<bool> {
    let (high, dev, both_dev) = match key {
        KeyCode::ShiftLeft => (
            kCGEventFlagMaskShift,
            NX_DEVICELSHIFTKEYMASK,
            NX_DEVICELSHIFTKEYMASK | NX_DEVICERSHIFTKEYMASK,
        ),
        KeyCode::ShiftRight => (
            kCGEventFlagMaskShift,
            NX_DEVICERSHIFTKEYMASK,
            NX_DEVICELSHIFTKEYMASK | NX_DEVICERSHIFTKEYMASK,
        ),
        KeyCode::ControlLeft => (
            kCGEventFlagMaskControl,
            NX_DEVICELCTLKEYMASK,
            NX_DEVICELCTLKEYMASK | NX_DEVICERCTLKEYMASK,
        ),
        KeyCode::ControlRight => (
            kCGEventFlagMaskControl,
            NX_DEVICERCTLKEYMASK,
            NX_DEVICELCTLKEYMASK | NX_DEVICERCTLKEYMASK,
        ),
        KeyCode::AltLeft => (
            kCGEventFlagMaskAlternate,
            NX_DEVICELALTKEYMASK,
            NX_DEVICELALTKEYMASK | NX_DEVICERALTKEYMASK,
        ),
        KeyCode::AltRight => (
            kCGEventFlagMaskAlternate,
            NX_DEVICERALTKEYMASK,
            NX_DEVICELALTKEYMASK | NX_DEVICERALTKEYMASK,
        ),
        KeyCode::MetaLeft => (
            kCGEventFlagMaskCommand,
            NX_DEVICELCMDKEYMASK,
            NX_DEVICELCMDKEYMASK | NX_DEVICERCMDKEYMASK,
        ),
        KeyCode::MetaRight => (
            kCGEventFlagMaskCommand,
            NX_DEVICERCMDKEYMASK,
            NX_DEVICELCMDKEYMASK | NX_DEVICERCMDKEYMASK,
        ),
        KeyCode::CapsLock => return Some((flags & kCGEventFlagMaskAlphaShift) != 0),
        _ => return None,
    };

    if (flags & high) == 0 {
        Some(false)
    } else if (flags & both_dev) != 0 {
        Some((flags & dev) != 0)
    } else {
        // High-level flag is active without left/right device bits (e.g. remapped or virtual keyboard).
        Some(true)
    }
}

fn flags_for_held_keys(held_keys: &HashSet<KeyCode>) -> u64 {
    let mut flags = 0u64;
    if held_keys.contains(&KeyCode::ShiftLeft) {
        flags |= kCGEventFlagMaskShift | NX_DEVICELSHIFTKEYMASK;
    }
    if held_keys.contains(&KeyCode::ShiftRight) {
        flags |= kCGEventFlagMaskShift | NX_DEVICERSHIFTKEYMASK;
    }
    if held_keys.contains(&KeyCode::ControlLeft) {
        flags |= kCGEventFlagMaskControl | NX_DEVICELCTLKEYMASK;
    }
    if held_keys.contains(&KeyCode::ControlRight) {
        flags |= kCGEventFlagMaskControl | NX_DEVICERCTLKEYMASK;
    }
    if held_keys.contains(&KeyCode::AltLeft) {
        flags |= kCGEventFlagMaskAlternate | NX_DEVICELALTKEYMASK;
    }
    if held_keys.contains(&KeyCode::AltRight) {
        flags |= kCGEventFlagMaskAlternate | NX_DEVICERALTKEYMASK;
    }
    if held_keys.contains(&KeyCode::MetaLeft) {
        flags |= kCGEventFlagMaskCommand | NX_DEVICELCMDKEYMASK;
    }
    if held_keys.contains(&KeyCode::MetaRight) {
        flags |= kCGEventFlagMaskCommand | NX_DEVICERCMDKEYMASK;
    }
    if held_keys.contains(&KeyCode::CapsLock) {
        flags |= kCGEventFlagMaskAlphaShift;
    }
    flags
}

impl MacPlayer {
    fn current_flags(&self) -> u64 {
        flags_for_held_keys(&self.held_keys)
    }

    fn post_event(&self, event: CGEventRef) -> Result<(), PlatformError> {
        if event.is_null() {
            return Err(PlatformError::InjectFailed(
                "CGEvent creation returned null".to_string(),
            ));
        }
        unsafe {
            CGEventSetIntegerValueField(event, kCGEventSourceUserData, INJECTED_EVENT_MAGIC);
            // Replace only modifier flag bits while keeping internal macOS flags (e.g. non-coalesced).
            let existing = CGEventGetFlags(event);
            let next_flags = (existing & !ALL_MODIFIER_FLAGS_MASK) | self.current_flags();
            CGEventSetFlags(event, next_flags);
            CGEventPost(kCGHIDEventTap, event);
            CFRelease(event as *const c_void);
        }
        Ok(())
    }

    fn post_key(&self, key: KeyCode, is_down: bool) -> Result<(), PlatformError> {
        let Some(vk) = key.to_macos_keycode() else {
            return Ok(());
        };
        let cg = unsafe { CGEventCreateKeyboardEvent(self.source, vk, is_down) };
        if cg.is_null() {
            return Err(PlatformError::InjectFailed(
                "CGEventCreateKeyboardEvent returned null".to_string(),
            ));
        }
        if key.is_modifier() || key == KeyCode::CapsLock {
            unsafe {
                CGEventSetType(cg, kCGEventFlagsChanged);
            }
        }
        self.post_event(cg)
    }

    fn next_click_state(&mut self, button: MouseButton) -> i64 {
        let now = Instant::now();
        let is_multi = match self.last_click {
            Some((prev_ts, prev_btn, px, py)) => {
                prev_btn == button
                    && now.saturating_duration_since(prev_ts).as_millis() <= 500
                    && ((self.cursor.x - px).powi(2) + (self.cursor.y - py).powi(2)).sqrt() <= 5.0
            }
            None => false,
        };
        self.current_click_state = if is_multi {
            (self.current_click_state + 1).min(3)
        } else {
            1
        };
        self.last_click = Some((now, button, self.cursor.x, self.cursor.y));
        self.current_click_state
    }
}

impl InputPlayer for MacPlayer {
    fn inject(&mut self, event: &EventKind) -> Result<(), PlatformError> {
        match *event {
            EventKind::MouseMoveAbs { x, y } => {
                self.cursor = CGPoint { x, y };
                let (ev_type, btn) = if self.held_buttons.contains(&MouseButton::Left) {
                    (kCGEventLeftMouseDragged, kCGMouseButtonLeft)
                } else if self.held_buttons.contains(&MouseButton::Right) {
                    (kCGEventRightMouseDragged, kCGMouseButtonRight)
                } else if !self.held_buttons.is_empty() {
                    (kCGEventOtherMouseDragged, kCGMouseButtonCenter)
                } else {
                    (kCGEventMouseMoved, kCGMouseButtonLeft)
                };
                let cg = unsafe { CGEventCreateMouseEvent(self.source, ev_type, self.cursor, btn) };
                self.post_event(cg)
            }
            EventKind::MouseMoveRel { dx, dy } => {
                self.cursor.x += dx as f64;
                self.cursor.y += dy as f64;
                let cg = unsafe {
                    CGEventCreateMouseEvent(
                        self.source,
                        kCGEventMouseMoved,
                        self.cursor,
                        kCGMouseButtonLeft,
                    )
                };
                self.post_event(cg)
            }
            EventKind::MouseDown { button } => {
                self.held_buttons.insert(button);
                let click_state = self.next_click_state(button);
                let (ev_type, cg_btn, btn_num) = match button {
                    MouseButton::Left => (kCGEventLeftMouseDown, kCGMouseButtonLeft, 0),
                    MouseButton::Right => (kCGEventRightMouseDown, kCGMouseButtonRight, 1),
                    MouseButton::Middle => (kCGEventOtherMouseDown, kCGMouseButtonCenter, 2),
                    MouseButton::Back => (kCGEventOtherMouseDown, 3, 3),
                    MouseButton::Forward => (kCGEventOtherMouseDown, 4, 4),
                };
                let cg =
                    unsafe { CGEventCreateMouseEvent(self.source, ev_type, self.cursor, cg_btn) };
                if !cg.is_null() {
                    unsafe {
                        CGEventSetIntegerValueField(cg, kCGMouseEventClickState, click_state);
                        if btn_num >= 2 {
                            CGEventSetIntegerValueField(cg, kCGMouseEventButtonNumber, btn_num);
                        }
                    }
                }
                self.post_event(cg)
            }
            EventKind::MouseUp { button } => {
                self.held_buttons.remove(&button);
                let click_state = self.current_click_state;
                let (ev_type, cg_btn, btn_num) = match button {
                    MouseButton::Left => (kCGEventLeftMouseUp, kCGMouseButtonLeft, 0),
                    MouseButton::Right => (kCGEventRightMouseUp, kCGMouseButtonRight, 1),
                    MouseButton::Middle => (kCGEventOtherMouseUp, kCGMouseButtonCenter, 2),
                    MouseButton::Back => (kCGEventOtherMouseUp, 3, 3),
                    MouseButton::Forward => (kCGEventOtherMouseUp, 4, 4),
                };
                let cg =
                    unsafe { CGEventCreateMouseEvent(self.source, ev_type, self.cursor, cg_btn) };
                if !cg.is_null() {
                    unsafe {
                        CGEventSetIntegerValueField(cg, kCGMouseEventClickState, click_state);
                        if btn_num >= 2 {
                            CGEventSetIntegerValueField(cg, kCGMouseEventButtonNumber, btn_num);
                        }
                    }
                }
                self.post_event(cg)
            }
            EventKind::MouseScroll { dx, dy } => {
                let cg = unsafe {
                    CGEventCreateScrollWheelEvent(self.source, kCGScrollEventUnitLine, 2, dy, dx)
                };
                self.post_event(cg)
            }
            EventKind::KeyDown { key } => {
                self.held_keys.insert(key);
                self.post_key(key, true)
            }
            EventKind::KeyUp { key } => {
                self.held_keys.remove(&key);
                self.post_key(key, false)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_modifier_state_with_and_without_device_bits() {
        // Standard Apple keyboard: high-level + left device bit
        let apple_lcmd = kCGEventFlagMaskCommand | NX_DEVICELCMDKEYMASK;
        assert_eq!(
            modifier_flag_is_down(KeyCode::MetaLeft, apple_lcmd),
            Some(true)
        );
        assert_eq!(
            modifier_flag_is_down(KeyCode::MetaRight, apple_lcmd),
            Some(false)
        );

        // External/remapped keyboard: only high-level command bit set
        assert_eq!(
            modifier_flag_is_down(KeyCode::MetaLeft, kCGEventFlagMaskCommand),
            Some(true)
        );
        assert_eq!(modifier_flag_is_down(KeyCode::MetaLeft, 0), Some(false));
    }

    #[test]
    fn builds_command_flags_with_device_mask() {
        let mut held = HashSet::new();
        assert_eq!(flags_for_held_keys(&held), 0);

        held.insert(KeyCode::MetaLeft);
        assert_eq!(
            flags_for_held_keys(&held),
            kCGEventFlagMaskCommand | NX_DEVICELCMDKEYMASK
        );

        held.remove(&KeyCode::MetaLeft);
        assert_eq!(flags_for_held_keys(&held), 0);
    }
}
