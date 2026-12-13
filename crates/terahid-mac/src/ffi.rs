//! C API の宣言。引数・戻り値は Apple の公開ヘッダーに合わせる。呼び出しの安全性は各呼び出し側で述べる。
use std::ffi::c_void;

pub type P = *mut c_void;

#[repr(C)]
pub struct TimebaseInfo {
    pub numer: u32,
    pub denom: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct CGPoint {
    pub x: f64,
    pub y: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct EventTypeSpec {
    pub event_class: u32,
    pub event_kind: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct HotKeyId {
    pub signature: u32,
    pub id: u32,
}

pub type TapCallback = extern "C" fn(P, u32, P, P) -> P;
pub type HidValueCallback = extern "C" fn(P, i32, P, P);
pub type CarbonHandler = extern "C" fn(P, P, P) -> i32;

/// `kCGEventSourceUserData`（合成イベントの印を入れるフィールド）
pub const FIELD_SOURCE_USER_DATA: u32 = 42;
pub const FIELD_KEYBOARD_AUTOREPEAT: u32 = 8;
pub const FIELD_KEYBOARD_KEYCODE: u32 = 9;
pub const FIELD_MOUSE_BUTTON_NUMBER: u32 = 3;
pub const FIELD_SCROLL_DELTA_AXIS_1: u32 = 11;
pub const FIELD_SCROLL_DELTA_AXIS_2: u32 = 12;

unsafe extern "C" {
    pub fn mach_absolute_time() -> u64;
    pub fn mach_timebase_info(info: *mut TimebaseInfo) -> i32;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    pub fn CGEventTapCreate(
        tap: u32,
        place: u32,
        options: u32,
        events_of_interest: u64,
        callback: TapCallback,
        user_info: P,
    ) -> P;
    pub fn CGEventTapEnable(tap: P, enable: bool);
    pub fn CGEventGetIntegerValueField(event: P, field: u32) -> i64;
    pub fn CGEventSetIntegerValueField(event: P, field: u32, value: i64);
    pub fn CGEventGetFlags(event: P) -> u64;
    pub fn CGEventGetLocation(event: P) -> CGPoint;
    pub fn CGEventCreate(source: P) -> P;
    pub fn CGEventCreateKeyboardEvent(source: P, keycode: u16, key_down: bool) -> P;
    pub fn CGEventCreateMouseEvent(source: P, mouse_type: u32, position: CGPoint, button: u32) -> P;
    pub fn CGEventPost(tap: u32, event: P);
    pub fn CGEventSourceCreate(state: i32) -> P;
    pub fn CGPreflightListenEventAccess() -> bool;
    pub fn CGRequestListenEventAccess() -> bool;
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    pub fn AXIsProcessTrusted() -> bool;
    pub fn AXIsProcessTrustedWithOptions(options: P) -> bool;
    pub static kAXTrustedCheckOptionPrompt: P;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    pub fn CFRelease(object: P);
    pub fn CFMachPortCreateRunLoopSource(alloc: P, port: P, order: isize) -> P;
    pub fn CFRunLoopGetCurrent() -> P;
    pub fn CFRunLoopAddSource(rl: P, source: P, mode: P);
    pub fn CFRunLoopRun();
    pub fn CFRunLoopStop(rl: P);
    pub fn CFRunLoopRunInMode(mode: P, seconds: f64, return_after_source_handled: bool) -> i32;
    pub fn CFSetGetCount(set: P) -> isize;
    pub fn CFSetGetValues(set: P, values: *mut P);
    pub fn CFDictionaryCreate(
        alloc: P,
        keys: *const P,
        values: *const P,
        count: isize,
        key_callbacks: *const u8,
        value_callbacks: *const u8,
    ) -> P;
    pub static kCFRunLoopCommonModes: P;
    pub static kCFRunLoopDefaultMode: P;
    pub static kCFBooleanTrue: P;
    pub static kCFTypeDictionaryKeyCallBacks: u8;
    pub static kCFTypeDictionaryValueCallBacks: u8;
}

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    pub fn IOHIDManagerCreate(alloc: P, options: u32) -> P;
    pub fn IOHIDManagerSetDeviceMatching(manager: P, matching: P);
    pub fn IOHIDManagerScheduleWithRunLoop(manager: P, run_loop: P, mode: P);
    pub fn IOHIDManagerOpen(manager: P, options: u32) -> i32;
    pub fn IOHIDManagerCopyDevices(manager: P) -> P;
    pub fn IOHIDDeviceOpen(device: P, options: u32) -> i32;
    pub fn IOHIDDeviceClose(device: P, options: u32) -> i32;
    pub fn IOHIDDeviceRegisterInputValueCallback(device: P, callback: HidValueCallback, context: P);
    pub fn IOHIDDeviceScheduleWithRunLoop(device: P, run_loop: P, mode: P);
    pub fn IOHIDValueGetTimeStamp(value: P) -> u64;
    pub fn IOHIDCheckAccess(request_type: u32) -> u32;
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    pub fn GetApplicationEventTarget() -> P;
    pub fn InstallEventHandler(
        target: P,
        handler: CarbonHandler,
        count: u32,
        list: *const EventTypeSpec,
        user_data: P,
        out_ref: *mut P,
    ) -> i32;
    pub fn GetEventParameter(
        event: P,
        name: u32,
        desired_type: u32,
        actual_type: *mut u32,
        buffer_size: usize,
        actual_size: *mut usize,
        data: *mut c_void,
    ) -> i32;
    pub fn RegisterEventHotKey(
        key_code: u32,
        modifiers: u32,
        id: HotKeyId,
        target: P,
        options: u32,
        out: *mut P,
    ) -> i32;
    pub fn UnregisterEventHotKey(hotkey: P) -> i32;
}
